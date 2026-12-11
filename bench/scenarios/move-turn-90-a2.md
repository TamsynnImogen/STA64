# move-turn-90-a2: a 90-degree turn under STA2 Classic

Tier: 1
Scene: move-a2

Profile STA2 Classic, the smooth movement model, on two invented craft (`fx_move_swift`, cruise 70, and
`fx_move_heavy`, cruise 45). Each is sent to a point 3000 away, 90 degrees off
its heading. It asks for full speed at once (no slowing to turn) and turns at
its full turn rate, the last of the turn eased by `turnControlAngle`.
Pins heading, position and speed along the turn, and that it is on its new
course (within 1.5 degrees: the eased tail stops short of the last degree) at
the end.

1. Scene "goto swift 3000 0 0"
2. Scene "goto heavy 8000 0 0"
3. Run until tick 60
4. Expect "swift" heading at tick 10 is 81.534 within 0.01
5. Expect "swift" heading at tick 20 is 89.94 within 0.01
6. Expect "swift" heading at tick 30 is 89.94 within 0.01
7. Expect "swift" heading at tick 45 is 89.94 within 0.01
8. Expect "swift" heading at tick 60 is 89.94 within 0.01
9. Expect "swift" x at tick 20 is 27.543 within 0.01
10. Expect "swift" z at tick 20 is 5.347 within 0.01
11. Expect "swift" speed at tick 20 is 91.0 within 0.01
12. Expect "swift" x at tick 45 is 135.414 within 0.01
13. Expect "swift" z at tick 45 is 5.46 within 0.01
14. Expect "swift" speed at tick 45 is 140.0 within 0.01
15. Expect "swift" heading is between 88.5 and 91.5
16. Expect "heavy" heading at tick 10 is 51.127 within 0.01
17. Expect "heavy" heading at tick 20 is 90.022 within 0.01
18. Expect "heavy" heading at tick 30 is 90.022 within 0.01
19. Expect "heavy" heading at tick 45 is 90.022 within 0.01
20. Expect "heavy" heading at tick 60 is 90.022 within 0.01
21. Expect "heavy" x at tick 20 is 5026.229 within 0.01
22. Expect "heavy" z at tick 20 is 11.748 within 0.01
23. Expect "heavy" speed at tick 20 is 90.0 within 0.01
24. Expect "heavy" x at tick 45 is 5101.229 within 0.01
25. Expect "heavy" z at tick 45 is 11.72 within 0.01
26. Expect "heavy" speed at tick 45 is 90.0 within 0.01
27. Expect "heavy" heading is between 88.5 and 91.5
