# move-start-stop-a2: start and stop under STA2 Classic

Tier: 1
Scene: move-a2

Profile STA2 Classic, the smooth movement model, on two invented craft (`fx_move_swift`, cruise 70, and
`fx_move_heavy`, cruise 45). Each is sent 1500 straight ahead from rest.
Acceleration is `1.3 combatSpeed forwardAccel` and braking the same; a craft
brakes to rest once inside `tooCloseToTurn` of its point and below half its
combat speed, so it may stop a little short. Pins the speed after 10 and 30
ticks, the tick it comes to rest and where.

1. Scene "goto swift 0 0 1500"
2. Scene "goto heavy 5000 0 1500"
3. Run 2 ticks
4. Wait up to 60 seconds until "swift" speed is 0
5. Expect "swift" speed at tick 351 is above 0
6. Expect "swift" speed at tick 352 is 0
7. Expect "swift" z at tick 352 is 1498.0 within 0.01
8. Expect "swift" x at tick 352 is 0 within 0.01
9. Wait up to 60 seconds until "heavy" speed is 0
10. Expect "heavy" speed at tick 518 is above 0
11. Expect "heavy" speed at tick 519 is 0
12. Expect "heavy" z at tick 519 is 1487.419 within 0.01
13. Expect "heavy" x at tick 519 is 5000 within 0.01
14. Expect "swift" speed at tick 10 is 45.5 within 0.01
15. Expect "swift" speed at tick 30 is 136.5 within 0.01
16. Expect "heavy" speed at tick 10 is 48.75 within 0.01
17. Expect "heavy" speed at tick 30 is 90.0 within 0.01
