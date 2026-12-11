# move-turn-180-a2: a 180-degree turn under STA2 Classic

Tier: 1
Scene: move-a2

Profile STA2 Classic, the smooth movement model, on two invented craft (`fx_move_swift`, cruise 70, and
`fx_move_heavy`, cruise 45). Each is sent to a point 3000 away, 180 degrees
off its heading. It asks for full speed at once (no slowing to turn) and turns
at its full turn rate, the last of the turn eased by
`turnControlAngle`. Pins heading, position and speed along the turn, and that
it is on its new course (within 1.5 degrees: the eased tail stops short of the
last degree) at the end.

1. Scene "goto swift 0 0 -3000"
2. Scene "goto heavy 5000 0 -3000"
3. Run until tick 60
4. Expect "swift" heading at tick 10 is 251.762 within 0.01
5. Expect "swift" heading at tick 20 is 179.878 within 0.01
6. Expect "swift" heading at tick 30 is 179.878 within 0.01
7. Expect "swift" heading at tick 45 is 179.878 within 0.01
8. Expect "swift" heading at tick 60 is 179.878 within 0.01
9. Expect "swift" x at tick 20 is -11.419 within 0.01
10. Expect "swift" z at tick 20 is -15.589 within 0.01
11. Expect "swift" speed at tick 20 is 91.0 within 0.01
12. Expect "swift" x at tick 45 is -11.189 within 0.01
13. Expect "swift" z at tick 45 is -123.46 within 0.01
14. Expect "swift" speed at tick 45 is 140.0 within 0.01
15. Expect "swift" heading is between 178.5 and 181.5
16. Expect "heavy" heading at tick 10 is 308.434 within 0.01
17. Expect "heavy" heading at tick 20 is 201.126 within 0.01
18. Expect "heavy" heading at tick 30 is 179.784 within 0.01
19. Expect "heavy" heading at tick 45 is 179.784 within 0.01
20. Expect "heavy" heading at tick 60 is 179.784 within 0.01
21. Expect "heavy" x at tick 20 is 4977.763 within 0.01
22. Expect "heavy" z at tick 20 is -0.033 within 0.01
23. Expect "heavy" speed at tick 20 is 90.0 within 0.01
24. Expect "heavy" x at tick 45 is 4975.123 within 0.01
25. Expect "heavy" z at tick 45 is -74.665 within 0.01
26. Expect "heavy" speed at tick 45 is 90.0 within 0.01
27. Expect "heavy" heading is between 178.5 and 181.5
