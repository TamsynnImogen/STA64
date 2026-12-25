# PR #2714: A craft going round a solid no longer gets stuck beside it

Evidence grade: not measured (STA64's own steering rule; the originals have no such detour).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| the point a craft confined to the map flies to when it goes round a round solid (field, planet, station outline) | all | the point a little past the tangent point; where the way there cut into the solid by a hair, on both sides, the craft was sent to the point of contact ahead or got no way at all, and stood until its order ended | the tangent point itself in that case, whose way keeps the whole steering margin | a craft must not get stuck beside a solid it can go round |
| a craft with more waypoints queued, while it goes round a solid | all with flight through waypoints | took a detour point within its lead distance for a waypoint it had reached and steered at the next leg, also into the solid; against a station it stood there | sees no queued legs until it is past the solid | a detour point is no waypoint of the course |
| a point at the edge of a solid, moved out of its steering margin | all with the smooth model or Armada I's | counted as reached only within the reach rigs deploy from; a class whose `tooCloseToTurn` is larger stopped short of it and stood until its order, and with it the rest of its route, ended | counts as reached where the flight model stops the craft | the craft cannot come nearer |
| the same point with more waypoints queued | all with flight through waypoints | the craft steered at the next leg a lead distance before the point, but the point stayed its target, so it could circle there until its order ended | the point is passed a lead distance before it, at cruise speed, like one clear of solids | a waypoint is flown through |
| a goal out of reach for the planner | all with the smooth model or Armada I's | the order ended within the reach rigs deploy from | also where the flight model stops the craft | same rule |
| passing a moving asteroid field with more waypoints queued | all with flight through waypoints | the point beside the field was taken for a waypoint, as above | sees no queued legs until past it | same rule |
