# A craft going round a solid no longer gets stuck beside it

## Follow-ups

- [ ] A single Armada I order at warp drops to impulse while it goes round a solid, because the end of its course is then the detour point (`kinematics::a1::decide`), but the moving-field forecast (`avoid::moving::moving_plan`) still expects warp speed. With legs queued the whole course decides, as before. Check whether single orders should keep warp too.
