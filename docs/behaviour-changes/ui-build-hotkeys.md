# PR #2642: Build keys come from the game's own key file

Armada I and STA64's own content are unchanged. Evidence for the original's side: read from the executables and the Fleet Operations hooks, static. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Build key of an item | Sta2Classic, Fo3, FleetOps4, Fo4 | The key its `hotkeyLabel` spelled. Roots spells its labels another way, so its items had no key. | The item's `bc_` control in `Input.map`. **An item without one has no key.** | The original reads no key from the label. |
| When it works | Sta2Classic, Fo3, FleetOps4, Fo4 | Only with the build page open and no modifier held. | Whatever menu is open; the control's `+` and `-` lines decide about modifiers. | The original never asks which menu is open. |
| Several yards of one class | Sta2Classic, Fo3, FleetOps4, Fo4 | One yard. | One item at every selected yard; with `A2FOMultiYardBuild` one yard, as before. | The command goes to every selected producer. |
| Producers of different classes | Sta2Classic, Fo3, FleetOps4, Fo4 | The first one built. | Nothing; in Roots the first class that has the item is asked, then every selected producer of it builds. | The original's rule; Roots changed it. |
| Items sharing a key | Sta2Classic, Fo3, FleetOps4, Fo4 | The first one was built. | Every one the producer can build. | The original fires all of them. |
| Module yards (`buildyard`) | Fo3, FleetOps4, Fo4 | Label keys on an open build page. | No build keys. | The hooks refuse them. |
| Build menu after a key | Sta2Classic, Fo3, FleetOps4, Fo4 | Stayed open. | Closes when the first unit is a construction ship or an evolving craft. | As the original. |
| STA64's own fixed keys (stop without a map control, formations, selection, build page, point defence, F7 to F11) | Sta2Classic, Fo3, FleetOps4, Fo4 | Acted as well as the item; **F10 left the match**. | Do nothing on a key that presses an item of a selected producer. They act while the game is paused, and on a station's key while several units are selected. | STA64's own: one press, one meaning. |
| A key the player bound under Controls | Sta2Classic, Fo3, FleetOps4, Fo4 | Acted as well as the item. | Acts alone. | STA64's own rule for every map key. |
| Tooltip of a special-weapon button | Sta2Classic, Fo3, FleetOps4, Fo4 | The weapon's `tooltip`; later only its `verboseTooltip`. | The `tooltip` and the `hotkeyLabel` text; later the same line and the `verboseTooltip`. | The original's composition. |
| No input map loaded | Sta2Classic, Fo3, FleetOps4, Fo4 | `hotkeyLabel` on the build page. | Unchanged. | STA64's own fallback. |
