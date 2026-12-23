# PR #2547: aiName: an unowned scavenger tows derelicts to its home

Evidence grade: read from the executable, static (stock Armada II; Roots, Fleet Operations 3.x and 4.0 run the same routine unpatched).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| unowned scavenger placed on the map: where a tow ends | Sta2Classic, Fo3, FleetOps4, Fo4 | towed the derelict to the nearest map edge, where both left the match | tows it to where the scavenger came into play; the derelict is taken there, the scavenger's hull and crew are restored and it stays | the salvage controller's home is its starting point, and it restores itself there |
| unowned scavenger with no derelict to take | Sta2Classic, Fo3, FleetOps4, Fo4 | flew to the nearest map edge | stays where it is | the idle search does nothing when it finds no derelict |
| salvage search timing | Sta2Classic, Fo3, FleetOps4, Fo4 | on STA64's own, faster timer | on the controller's own, slower timer, and only while the scavenger is idle | the controller's idle step searches on a timer |
| two scavengers after one derelict | Sta2Classic, Fo3, FleetOps4, Fo4 | the first to search reserved it and the other took another derelict | both may pick it; the farther one gives up and flies home | the controller lets the closer scavenger keep it |
| what a scavenger needs to go for a derelict | Sta2Classic, Fo3, FleetOps4, Fo4 | a share of its special energy | a fixed share of its hull; it also gives up when a hiding nebula covers the derelict | the controller tests the hull share and the target-disabling nebula, not special energy |
| salvage controller on another class | Sta2Classic, Fo3, FleetOps4, Fo4 | only the scavenger class towed | an unowned craft of any class that names the salvage controller and carries a tractor tows | the controller never reads the class |
