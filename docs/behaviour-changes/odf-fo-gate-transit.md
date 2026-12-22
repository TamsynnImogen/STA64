# PR #2482: Fleet Operations wormhole gates transit as stock Armada II

Evidence grade for every row: read from the executable, static (stock Armada II and every Fleet
Operations engine: the gate, queue, spline and transport routines are byte-identical; the Roots
rows are changes in the Roots engine, the stuffed-gate and sounding-end rows follow from the stock
gate step). Nothing measured on the originals.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| gate transit | Fo3, FleetOps4, Fo4 (Roots) | a craft reaching a map gate (one no script had stuffed or set to expire) was set down at once on a free ring spot beside the partner | it joins the entry queue, flies the entry spline into the gate, is moved to the partner's centre and flies the exit spline out ahead along its arrival heading, as in stock Armada II | the Fleet Operations engines run the stock routines unchanged |
| gate opening and closing | Fo3, FleetOps4, Fo4 | such gates never opened or closed (no scale animation, no `openSound`/`closeSound`) | the pair opens for an entering craft and closes after the last one leaves, over `AnimationTime`, with the sounds | same |
| gate keys `AnimationTime`, `ClosedScale`, `OpenScale`, `SpeedEffectRange`, `MaxSpeedFactor`, `ScaleEffectRange`, `MaxScaleFactor` | Fo3, FleetOps4, Fo4 | no effect | applied, with the stock defaults when absent | same |
| craft in transit | Fo3, FleetOps4, Fo4 | no transit state | hold fire, cannot be steered, and start no idle attack while in a queue | same |
| which end sounds `openSound` | Sta2Classic, Fo3, FleetOps4, Fo4 | the lower id of the pair | the gate the craft goes into (a script-stuffed craft: the stuffed gate); both ends at once: the lower id (INTERIM) | a closed gate opens only for its own entry queue |
| which end sounds `closeSound` | Sta2Classic, Fo3, FleetOps4, Fo4 | the lower id of the pair | the end whose queue did not hold the last craft (an ordinary trip: the entry gate; a stuffed craft: the stuffed gate's partner); both or neither (the last craft died): the lower id (INTERIM) | the first gate step that sees all four queues empty belongs to that end |
| `percentNebulaWarn` exactly +0.0 | Fo4 (Roots) | no effect on gates | the craft takes no routed way through a gate pair, and the gate cursor shows the plain move for a selection of such craft only; a move ordered onto the gate still goes through | the Roots entry check tests the craft's copy of that value |
| order after the exit queue, cargo ship | Fo4 (Roots) | resumed the move it carried through | takes up its trade route instead (idle when it has none) | the Roots exit-queue step gives trading to cargo processes |
