# PR #2829: Area launchers never miss and spare construction sites, and the first scrambler counts

Profiles: Sta2Classic, Fo3, FleetOps4, Fo4. Native too, which shares the code. Armada I is unchanged. Evidence grade: read from the executables and hooks, static; not measured in a running game.

| key / rule | before (STA64) | after |
|---|---|---|
| Hit roll of an area launcher (`areacannon`, `areamissile`) whose ordnance flies, on an effect object, as a gained weapon or as a craft's regular weapon | Rolled like a gun: `hitChance`, the speed terms or a sensor scrambler could make it miss | Never rolls and always hits, as area launchers with at-once ordnance and special ones already did |
| Several sensor scramblers (`affectorType = 2`) over one craft | The largest `percentReduction` counted | The one switched on first counts |
| Targets of an area launcher that is not `special` and searches for itself: on an effect object, as a gained weapon, or with probes | Took stations under construction too | Passes over them; a finished station is hit as before |
