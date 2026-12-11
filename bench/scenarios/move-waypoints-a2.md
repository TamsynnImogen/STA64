# move-waypoints-a2: a waypoint chain under STA2 Classic

Tier: 1
Scene: move-a2

Profile STA2 Classic, the smooth movement model, on two invented craft (`fx_move_swift`, cruise 70, and
`fx_move_heavy`, cruise 45). The first two are sent along (0,1500),
(1500,1500), (1500,3000) from their start, the last two legs queued. With
`pathLeadDistance` they move on to the next leg before reaching a waypoint and
take both corners near cruise speed, stopping only at the end. Pins cruise
speed through both corners, the tick each comes to rest and where.

1. Scene "goto swift 0 0 1500"
2. Scene "goto swift 1500 0 1500 queue"
3. Scene "goto swift 1500 0 3000 queue"
4. Scene "goto heavy 5000 0 1500"
5. Scene "goto heavy 6500 0 1500 queue"
6. Scene "goto heavy 6500 0 3000 queue"
7. Run 2 ticks
8. Wait up to 60 seconds until "swift" speed is 0
9. Expect "swift" speed at tick 62 is above 63.0
10. Expect "swift" speed at tick 122 is above 63.0
11. Expect "swift" speed at tick 182 is above 63.0
12. Expect "swift" speed at tick 242 is above 63.0
13. Expect "swift" speed at tick 302 is above 63.0
14. Expect "swift" speed at tick 362 is above 63.0
15. Expect "swift" speed at tick 422 is above 63.0
16. Expect "swift" speed at tick 482 is above 63.0
17. Expect "swift" speed at tick 542 is above 63.0
18. Expect "swift" speed at tick 602 is above 63.0
19. Expect "swift" speed at tick 662 is above 63.0
20. Expect "swift" speed at tick 956 is above 0
21. Expect "swift" speed at tick 957 is 0
22. Expect "swift" x at tick 957 is 1501.09 within 0.01
23. Expect "swift" z at tick 957 is 2997.556 within 0.01
24. Wait up to 60 seconds until "heavy" speed is 0
25. Expect "heavy" speed at tick 31 is above 40.5
26. Expect "heavy" speed at tick 91 is above 40.5
27. Expect "heavy" speed at tick 151 is above 40.5
28. Expect "heavy" speed at tick 211 is above 40.5
29. Expect "heavy" speed at tick 271 is above 40.5
30. Expect "heavy" speed at tick 331 is above 40.5
31. Expect "heavy" speed at tick 391 is above 40.5
32. Expect "heavy" speed at tick 451 is above 40.5
33. Expect "heavy" speed at tick 511 is above 40.5
34. Expect "heavy" speed at tick 571 is above 40.5
35. Expect "heavy" speed at tick 631 is above 40.5
36. Expect "heavy" speed at tick 691 is above 40.5
37. Expect "heavy" speed at tick 751 is above 40.5
38. Expect "heavy" speed at tick 811 is above 40.5
39. Expect "heavy" speed at tick 871 is above 40.5
40. Expect "heavy" speed at tick 931 is above 40.5
41. Expect "heavy" speed at tick 991 is above 40.5
42. Expect "heavy" speed at tick 1051 is above 40.5
43. Expect "heavy" speed at tick 1111 is above 40.5
44. Expect "heavy" speed at tick 1171 is above 40.5
45. Expect "heavy" speed at tick 1231 is above 40.5
46. Expect "heavy" speed at tick 1291 is above 40.5
47. Expect "heavy" speed at tick 1351 is above 40.5
48. Expect "heavy" speed at tick 1411 is above 40.5
49. Expect "heavy" speed at tick 1451 is above 0
50. Expect "heavy" speed at tick 1452 is 0
51. Expect "heavy" x at tick 1452 is 6501.078 within 0.01
52. Expect "heavy" z at tick 1452 is 2987.607 within 0.01
