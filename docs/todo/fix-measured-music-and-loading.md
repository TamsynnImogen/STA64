# Menu music and loading screen after the measurements (#2640)

## Needs your check

- [?] The original Roots: play a match, go back to the menu and listen: the shell track first, then a new order. Measured in Fleet Operations 4, inferred for Roots.
- [?] Load a match in a wide window with a mod whose loading sky has stars: the sky shows beside the picture, on both sides, in the colours the map view gives it. Not looked at in a rendered frame yet.

## Follow-ups

- [ ] The original redraws the loading bar in steps (measured); STA64's bar grows evenly. Take over the steps or accept the difference.
- [ ] Match music finds a race's file by its stem, so a race that names a `.wav` also plays an `.ogg`. The menu list of Fleet Operations 4 and Roots asks for the exact file (measured); measure whether a match does too.
