# move-waypoints-fo: a waypoint chain under FO4

Tier: 1
Scene: move-fo

Profile FO4, the smooth movement model, on three invented craft (`fx_move_light`, `fx_move_medium`,
`fx_move_massive`: cruise 170, 110 and 65).
The first two are sent along (0,1500), (1500,1500), (1500,3000) from their
start, the last two legs queued. With `pathLeadDistance` they move on to the
next leg before reaching a waypoint and take both corners near cruise speed,
stopping only at the end. Pins cruise speed through both corners, the tick
each comes to rest and where.

1. Scene "goto light 0 0 1500"
2. Scene "goto light 1500 0 1500 queue"
3. Scene "goto light 1500 0 3000 queue"
4. Scene "goto medium 5000 0 1500"
5. Scene "goto medium 6500 0 1500 queue"
6. Scene "goto medium 6500 0 3000 queue"
7. Run 2 ticks
8. Wait up to 60 seconds until "light" speed is 0
9. Expect "light" speed at tick 131 is above 153.0
10. Expect "light" speed at tick 191 is above 153.0
11. Expect "light" speed at tick 251 is above 153.0
12. Expect "light" speed at tick 311 is above 153.0
13. Expect "light" speed at tick 371 is above 153.0
14. Expect "light" speed at tick 431 is above 153.0
15. Expect "light" speed at tick 491 is above 153.0
16. Expect "light" speed at tick 810 is above 0
17. Expect "light" speed at tick 811 is 0
18. Expect "light" x at tick 811 is 1501.728 within 0.01
19. Expect "light" z at tick 811 is 2999.814 within 0.01
20. Wait up to 60 seconds until "medium" speed is 0
21. Expect "medium" speed at tick 131 is above 99.0
22. Expect "medium" speed at tick 191 is above 99.0
23. Expect "medium" speed at tick 251 is above 99.0
24. Expect "medium" speed at tick 311 is above 99.0
25. Expect "medium" speed at tick 371 is above 99.0
26. Expect "medium" speed at tick 431 is above 99.0
27. Expect "medium" speed at tick 491 is above 99.0
28. Expect "medium" speed at tick 551 is above 99.0
29. Expect "medium" speed at tick 611 is above 99.0
30. Expect "medium" speed at tick 671 is above 99.0
31. Expect "medium" speed at tick 731 is above 99.0
32. Expect "medium" speed at tick 791 is above 99.0
33. Expect "medium" speed at tick 1193 is above 0
34. Expect "medium" speed at tick 1194 is 0
35. Expect "medium" x at tick 1194 is 6501.74 within 0.01
36. Expect "medium" z at tick 1194 is 2999.772 within 0.01
