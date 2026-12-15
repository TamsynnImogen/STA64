# Station box steering (#1865)

## Needs your check

- [?] Rotation-enabled profiles: order a ship across the gap between two long stations placed close together, and round a station that lies on its leg; it should arrive and not loop (bench or play).

## Follow-ups

- [x] Confinement detour fallback (`contact`, the "leg only skims the blocker" test) still uses the box's bounding circle for its centre and ring; only the leg test and the aim points moved to the box. Move them if a confined craft is seen holding beside a box. (accepted: Confinement detour fallback uses bounding circle; fix only if seen)
- [ ] Native flight model only: a craft that reaches its goal slightly off its nose after a long curve can circle it for ever at its minimum speed (the alignment floor keeps it outside the arrival distance). Seen with the box layout of the #1865 tests under the Native profile, which never has station rotation in play; the Armada II family model arrives. Kinematics, not steering. (build-ready: No per-game rule needed: Native profile only (STA64's own flight model); the Armada II family model arrives)
- [ ] Of several boxes on a leg, steering goes round the one whose centre projects nearest along the leg, not the one the leg enters first; a long box lying along the leg can be passed over for a shorter one behind it. Rank by entry distance if a craft is seen picking the far box. (build-ready: No per-game rule needed: STA64's own station box steering (the originals have no box steering; they route by the path planner and push goals out of objects))
- [x] A box corner aim point can lie inside a neighbouring box or outside the map when two boxes nearly touch or a box sits at the border; outside confinement nothing checks it, and separation alone keeps the craft out. The route planner normally routes such cases first. (accepted: Corner aim point edge case when boxes nearly touch; separation covers it)
- [x] Box-shaped asteroid field regions (only the fake content makes them today) are steered round by the same box test in every profile, not only with station rotation; the behaviour record names station boxes only. (accepted: Box regions only from fake content today; behaviour record wording)
