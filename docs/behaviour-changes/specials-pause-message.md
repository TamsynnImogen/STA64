# PR #2800: The computer warns of a pause, with the event `hitChanceMod` picks in Roots

Profiles: Sta2Classic, Fo3, FleetOps4, Fo4. Evidence grade of every row: read from the executables, static; not measured in a running game.

| key / rule | before (STA64) | after |
|---|---|---|
| A `temporal` ordnance takes hold | Nothing was said | The engine's warning event is triggered at that place: its sound, its `Text` as a notice and its `Marker` as a ring on the minimap. Not `Global`: for the launching team only |
| `hitChanceMod` on the launcher of a `temporal` ordnance (Fo4) | No effect | Picks another of the engine's events by number |
| A `Global` pause warning whose `Marker` has `shrink 0.023` or `0.024` (Fo4) | Not read | Only the launching team and its allies get it, or only its enemies |

Armada I and Native are unchanged.
