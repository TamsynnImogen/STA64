# The HUD's install tests on the graphics card (UI-60)

## Follow-ups

- [x] HUD tests that draw an installed game on the graphics card (`STA64_GPU_TESTS=1`): some fail on `main`, in the same places before and after UI-58 to UI-60, with each of the Armada I, Armada II and Roots installs. Many expect another game's install than the one given and should skip there; for the others (tooltips of buildings and of build costs, names of control groups) find out whether the test or the drawing is out of date.
