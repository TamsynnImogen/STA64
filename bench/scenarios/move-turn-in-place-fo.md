# move-turn-in-place-fo: turning at rest under FO4

Tier: 1
Scene: move-fo

Profile FO4, the smooth movement model, on three invented craft (`fx_move_light`, `fx_move_medium`,
`fx_move_massive`: cruise 170, 110 and 65).
Each is sent to a point 300 to its right. `turnOmegaFractionAtRest` and
`turnAlphaFractionAtRest` change nothing at or below impulse speed, so every
craft turns from rest at its full rate. Pins the heading after 1, 15 and 30 ticks and how
far it has run forward by then.

1. Scene "goto light 300 0 0"
2. Scene "goto medium 5300 0 0"
3. Scene "goto massive 10300 0 0"
4. Run 60 ticks
5. Expect "light" heading at tick 1 is 0.089 within 0.01
6. Expect "light" heading at tick 15 is 20.089 within 0.01
7. Expect "light" heading at tick 30 is 71.306 within 0.01
8. Expect "light" z at tick 30 is 20.499 within 0.01
9. Expect "medium" heading at tick 1 is 0.066 within 0.01
10. Expect "medium" heading at tick 15 is 12.999 within 0.01
11. Expect "medium" heading at tick 30 is 51.68 within 0.01
12. Expect "medium" z at tick 30 is 15.701 within 0.01
13. Expect "massive" heading at tick 1 is 0.04 within 0.01
14. Expect "massive" heading at tick 15 is 7.681 within 0.01
15. Expect "massive" heading at tick 30 is 30.725 within 0.01
16. Expect "massive" z at tick 30 is 10.102 within 0.01
