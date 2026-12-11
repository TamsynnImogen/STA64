# move-turn-in-place-a2: turning at rest under STA2 Classic

Tier: 1
Scene: move-a2

Profile STA2 Classic, the smooth movement model, on two invented craft (`fx_move_swift`, cruise 70, and
`fx_move_heavy`, cruise 45). Each is sent to a point 300 to its right.
`turnOmegaFractionAtRest` and `turnAlphaFractionAtRest` change nothing at or
below impulse speed, so both turn from rest at their full rate (read from the
executable, static). Pins the heading after 1, 15 and 30 ticks and how far it
has run forward by then.

1. Scene "goto swift 300 0 0"
2. Scene "goto heavy 5300 0 0"
3. Run 60 ticks
4. Expect "swift" heading at tick 1 is 1.103 within 0.01
5. Expect "swift" heading at tick 15 is 90.716 within 0.01
6. Expect "swift" heading at tick 30 is 90.716 within 0.01
7. Expect "swift" z at tick 30 is 4.581 within 0.01
8. Expect "heavy" heading at tick 1 is 0.516 within 0.01
9. Expect "heavy" heading at tick 15 is 83.843 within 0.01
10. Expect "heavy" heading at tick 30 is 91.38 within 0.01
11. Expect "heavy" z at tick 30 is 10.704 within 0.01
