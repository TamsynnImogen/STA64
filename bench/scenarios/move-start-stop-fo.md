# move-start-stop-fo: start and stop under FO4

Tier: 1
Scene: move-fo

Profile FO4, the smooth movement model, on three invented craft (`fx_move_light`, `fx_move_medium`,
`fx_move_massive`: cruise 170, 110 and 65).
Each is sent 1500 straight ahead from rest. Acceleration is `1.3 combatSpeed
forwardAccel` and braking the same (these fixtures set no `backwardAccel`, so
the Fleet Operations braking to a stop, `brake_accel`, is not exercised); a craft brakes to rest once inside
`tooCloseToTurn` of its point and below half its combat speed, so it may stop
a little short. Pins the speed after 10 and 30 ticks, the tick it comes to
rest and where.

1. Scene "goto light 0 0 1500"
2. Scene "goto medium 5000 0 1500"
3. Scene "goto massive 10000 0 1500"
4. Run 2 ticks
5. Wait up to 60 seconds until "light" speed is 0
6. Expect "light" speed at tick 357 is above 0
7. Expect "light" speed at tick 358 is 0
8. Expect "light" z at tick 358 is 1500.0 within 0.01
9. Expect "light" x at tick 358 is 0 within 0.01
10. Wait up to 60 seconds until "medium" speed is 0
11. Expect "medium" speed at tick 501 is above 0
12. Expect "medium" speed at tick 502 is 0
13. Expect "medium" z at tick 502 is 1500.0 within 0.01
14. Expect "medium" x at tick 491 is 5000 within 0.01
15. Wait up to 60 seconds until "massive" speed is 0
16. Expect "massive" speed at tick 784 is above 0
17. Expect "massive" speed at tick 785 is 0
18. Expect "massive" z at tick 785 is 1500.0 within 0.01
19. Expect "massive" x at tick 741 is 10000 within 0.01
20. Expect "light" speed at tick 10 is 18.417 within 0.01
21. Expect "light" speed at tick 30 is 55.25 within 0.01
22. Expect "medium" speed at tick 10 is 11.917 within 0.01
23. Expect "medium" speed at tick 30 is 35.75 within 0.01
24. Expect "massive" speed at tick 10 is 7.042 within 0.01
25. Expect "massive" speed at tick 30 is 21.125 within 0.01
