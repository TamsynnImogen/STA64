# PR #2373: Pathfinding: formation followers keep clear of solids (ADR 0011 G5)

Evidence grade: STA64's own rule (ADR 0011 G5, "Solids"); not measured. The originals plan
without the mover's size and leave a follower to its steering (read from the executables,
static).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| formation move: follower whose slot lane or way back to its slot meets a solid (asteroid field, station, planet) other than the leader's berth or a solid the leader is inside | all (Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, Roots, Native) | steers at its slot; avoidance pushes it round the solid on its own side, or it is held against the solid (blocked order) | steers along the leader's track (planning its way there when a solid stands between) and is paced to its place in the file (its slot's distance behind the leader, or ahead of it for a forward slot; Armada I: replaces the follower cap for that tick); returns to its slot once lane and way back are clear | the group stays together and passes a gap its leader planned for; no member is held at a solid |
| group move: shifted point on the way within the follower's body of a solid the leader's point is clear of | all | kept: the follower flies at a point in the solid and avoidance or collision stops it short | left out; the follower's own planning connects the points either side | as hazard nebulae (#1543): no member aims into a solid |
| a destination slot touching a solid; slots while the leader holds no order | all | as before | unchanged | the nebula rule's limits (#1543) |
