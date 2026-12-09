# STA64 Native and standalone Testbed checklist

Use the matching group launcher and select **Single Player → Testbed Scenarios**. The scenario briefing lists the enabled switches and their known limits. The base mod supplies shared content. Group mods select the features at mount time. Sandbox exercises the combination. See [the result template](README.md#checklists-and-recording-results).

| ID | Group and switches exercised | Procedure and expected outcome | Status |
|---|---|---|---|
| N-01 | Base | Start empty and skirmish maps from a clean directory with no original game. Choose both factions and check starting units, models, launch and match exit. | NT |
| N-02 | Combat · normal weapon and ordnance rules | Attack from different angles. Check arcs, firing cadence, weapon eligibility, impacts, damage and end on enemy defeat. | NT |
| N-03 | Defence · shields, point-defence and crew loss | Attack the defence formation with torpedoes. Observe facing damage, point-defence cycles and continued combat once shields fall. | NT |
| N-04 | Behaviour · targeting, assist, attack/transport movement and warp rules | Let units act autonomously, then issue attack and movement orders. Compare idle reactions, group movement and warp where the map provides a route. | NT |
| N-05 | Economy · resource, officer and payment rules | Build mining capacity and watch extraction, return, delivery and build payments. Save during extraction and again during unloading. Reload each save and check the beam or berth pose, hold and credited stock. Achieve the briefing's resource goal. Try trade in a compatible skirmish. | NT |
| N-06 | Production · yard, rig, upgrade and rotation switches | Build through the research and yard requirements to the battleship. Check queues, cancellation, placement, rotation and the win objective. | NT |
| N-07 | Fleet · experience, identity and fleet system switches | Form and fight equal fleets. Record wins/losses and observed experience and fleet behaviour. Use the briefing's limits for unimplemented handling. | NT |
| N-08 | Sandbox · all test switches except A1 compatibility | Use a free-play match for formation, repair, recrewing, boarding and supported traversal. Save during activity, reload, exit to menu, and launch another group. | NT |

Breeders, squadrons, wreckage and craft identity are declared switches with incomplete or absent engine behaviour. Related systems can operate independently of a switch. Use the shipped briefing to record the expected status and report failures of implemented behaviour. For each report record the group, map, factions, orders, briefing text for the switch, results and capture.

For a mounted-turret fixture, use two separately named yaw pivots and pitch nodes with a `<mount>_muzzle` under each barrel. Put a target above and to one side of the ship and another astern. Save while the mounts traverse, then compare their angles, firing and shield impacts after loading. In Stock and Remaster, check that each muzzle flash starts at its own barrel and that each projectile leaves the same point. Repeat with the ship turned 90 degrees and compare a fixed beam's attachment while the ship is moving.
