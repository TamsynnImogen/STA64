# PR #2014: Move orders take a goal height: Shift and mouse in Armada II, Tab waypoints queue

Evidence grade: read from the executable, static (Armada II and the Fleet Operations hook); not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Shift at a right-click on open space or the minimap | Sta2Classic, Native; Fo3, FleetOps4, Fo4 where `DISABLE_HEIGHT_CHANGE` is not 1 | queued the move | gives an unqueued move; Shift held without a mouse button lifts or lowers the order point. The player setting "Shift queues orders (legacy)" restores the old rule and moves the gesture to `height_modifier` | Armada II reads Shift as the height gesture and does not queue with it |
| Queueing moves | all | Shift only | Tab (`enter_waypoint`) held: right-clicks lay waypoints, each with its own height; letting go sends one move per point, the first replacing the orders, the rest queued. Shift still queues where the gesture is off | the originals' waypoint key |
| Tab and the strategic icons | all | the icon mode cycled when Tab went down | it cycles when Tab is let go without having laid a waypoint | Tab is also the waypoint key |
| Height of a main-view move, warp move, patrol, rally or other point pick | all | the plane at the selection's mean height, every frame | the order point: the plane from `cfgTACTICAL_WHERE_MODE` (absent: 3, a height kept per selection), lifted by the gesture; Armada I: midway between `SHIP_COMBAT_FLOOR` and `SHIP_COMBAT_CEILING`; Roots' shipped mode puts it on the zero plane | the originals' order point rule |
| Height of a minimap order | all | the selection's mean height | a warp move: the main view's order point height; every other order: midway between `SHIP_COMBAT_FLOOR` and `SHIP_COMBAT_CEILING` | the originals' minimap rule |
| Armed Armada I patrol waypoints | Sta1Classic | at the first patrolling craft's height | on the Armada I order plane | the same order point rule |
