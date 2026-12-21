# PR #2420: AI craft retreat to repair (`retreatStrength`, `crewRetreatRatio`, `crewRedStatus`)

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `retreatStrength`, `crewRetreatRatio`, `crewRedStatus` | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | Computer-controlled craft never auto-retreated to repair when shields, hull, or crew ran low. | Computer-controlled craft retreat to an eligible repair yard (or warp to a stand-in point at the team's start under FO hooks when no yard is available (the original's point is not established)) when attacking and recently hit below `retreatStrength`, or below `crewRetreatRatio` with sufficient team crew reserve; in Armada II and Fleet Operations, idle craft also retreat using `crewRedStatus`. Starbases and special-forces craft are skipped. | Matches the original engines' craft retreat-to-repair rules (read from the executables and hooks, static; Armada I restricted to AI-owned craft until bench-confirmed). |
