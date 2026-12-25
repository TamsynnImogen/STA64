# A craft going round a solid no longer gets stuck beside it

## Follow-ups

- [ ] A single Armada I order at warp drops to impulse while it goes round a solid, because the end of its course is then the detour point (`kinematics::a1::decide`), but the moving-field forecast (`avoid::moving::moving_plan`) still expects warp speed. With legs queued the whole course decides, as before. Check whether single orders should keep warp too.
- [ ] A goal the planner cannot reach ends the order only in the grid cell of the nearest reachable point (`nav::plan`, `Plan::Stop`). A class that the flight model stops farther out (`tooCloseToTurn`) stands before that cell until the stuck-order watch ends its order. Let it arrive where it stops, as a point at the edge of a solid does.
- [ ] Add a test for a craft with legs queued that passes a moving asteroid field: it must see no queued legs until it is past the field. The rule is tested on standing fields only.
- [ ] A point inside a craft's turning circle: Armada I's flight model stops there when the circle is wider than `tooCloseToTurn` (`kinematics::a1`), and the smooth model stops steering there (`inside_circle`, `kinematics.rs`). `production::arrival_reach` knows neither radius, so such a class can still stand before a point at the edge of a solid. Pass the radius in.
- [ ] `kinematics/a1.rs` and `kinematics/borg.rs` keep their own copies of the speed share under which a craft has arrived (half); the smooth model has `arrive_share`. Use `Model::arrival_speed` or one shared function in all three.
