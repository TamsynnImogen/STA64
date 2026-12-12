# Station box steering (#1865)

## Needs your check

- [?] Rotation-enabled profiles: order a ship across the gap between two long stations placed close together, and round a station that lies on its leg; it should arrive and not loop (bench or play).

## Follow-ups

- [ ] Confinement detour fallback (`contact`, the "leg only skims the blocker" test) still uses the box's bounding circle for its centre and ring; only the leg test and the aim points moved to the box. Move them if a confined craft is seen holding beside a box.
- [ ] A craft that reaches its goal at speed after a long curve can circle it at minimum speed for a while (arrival kinematics, seen in the new far-leg test); not caused by steering, not investigated.
