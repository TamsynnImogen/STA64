# move-turn-180-fo: a 180-degree turn under FO4

Tier: 1
Scene: move-fo

Profile FO4, the smooth movement model, on three invented craft (`fx_move_light`, `fx_move_medium`,
`fx_move_massive`: cruise 170, 110 and 65).
Each is sent to a point 3000 away, 180 degrees off its heading. It asks for
full speed at once (no slowing to turn) and turns at the rate its speed
allows, the last of the turn eased by `turnControlAngle`. Pins heading,
position and speed along the turn, and that it is on its new course (within
1.5 degrees: the eased tail stops short of the last degree) at the end.

1. Scene "goto light 0 0 -3000"
2. Scene "goto medium 5000 0 -3000"
3. Scene "goto massive 10000 0 -3000"
4. Run until tick 120
5. Expect "light" heading at tick 15 is 339.911 within 0.01
6. Expect "light" heading at tick 30 is 279.643 within 0.01
7. Expect "light" heading at tick 60 is 180.3 within 0.01
8. Expect "light" heading at tick 90 is 179.076 within 0.01
9. Expect "light" heading at tick 120 is 179.076 within 0.01
10. Expect "light" x at tick 30 is -15.856 within 0.01
11. Expect "light" z at tick 30 is 20.014 within 0.01
12. Expect "light" speed at tick 30 is 55.25 within 0.01
13. Expect "light" x at tick 90 is -52.424 within 0.01
14. Expect "light" z at tick 90 is -180.119 within 0.01
15. Expect "light" speed at tick 90 is 165.75 within 0.01
16. Expect "light" heading is between 178.5 and 181.5
17. Expect "medium" heading at tick 15 is 347.001 within 0.01
18. Expect "medium" heading at tick 30 is 308.004 within 0.01
19. Expect "medium" heading at tick 60 is 200.356 within 0.01
20. Expect "medium" heading at tick 90 is 179.13 within 0.01
21. Expect "medium" heading at tick 120 is 179.13 within 0.01
22. Expect "medium" x at tick 30 is 4992.732 within 0.01
23. Expect "medium" z at tick 30 is 15.7 within 0.01
24. Expect "medium" speed at tick 30 is 35.75 within 0.01
25. Expect "medium" x at tick 90 is 4946.276 within 0.01
26. Expect "medium" z at tick 90 is -92.769 within 0.01
27. Expect "medium" speed at tick 90 is 107.25 within 0.01
28. Expect "medium" heading is between 178.5 and 181.5
29. Expect "massive" heading at tick 15 is 352.319 within 0.01
30. Expect "massive" heading at tick 30 is 329.275 within 0.01
31. Expect "massive" heading at tick 60 is 242.142 within 0.01
32. Expect "massive" heading at tick 90 is 184.868 within 0.01
33. Expect "massive" heading at tick 120 is 179.086 within 0.01
34. Expect "massive" x at tick 30 is 9997.354 within 0.01
35. Expect "massive" z at tick 30 is 10.102 within 0.01
36. Expect "massive" speed at tick 30 is 21.125 within 0.01
37. Expect "massive" x at tick 90 is 9946.511 within 0.01
38. Expect "massive" z at tick 90 is -27.35 within 0.01
39. Expect "massive" speed at tick 90 is 63.375 within 0.01
40. Expect "massive" heading is between 178.5 and 181.5
