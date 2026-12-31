# Game setup: AI build-time, AI resource-cost and unit cost sliders

## Needs your check

- [x] Stock Armada II, Advanced Options: one dialog for instant action and multiplayer, with two columns of lists and check boxes. The sliders for resource cost, damage, build time, cost, game speed and map depth are in the same dialog, build time on the right (read from the executable, static). STA64 puts three of them in rows of its own. A frame of the original is still a good check. (done: in the PR of `fix/setup-and-loading`; the options STA64 does not have yet are in `fix-setup-and-loading.md`)
- [x] In the lobby the host opens the same Advanced Options dialog (read from the executable, static). In Roots: four lists and three check boxes on the left, six sliders on the right (game speed, weapon strength, ship build time, the computer's build time and cost, global cost), then OK, Cancel and Default (measured). Move STA64's three sliders from the chat area into such a dialog. (done: in the PR of `fix/setup-and-loading`)
- [?] Fleet Operations hooks: the build-cost getters' arithmetic (unit cost modifier times the handicapped AI factor, then truncated) is taken to be the stock engine's; the hooks' own getters were not read separately.

## Follow-ups

- [x] A computer team's build time takes the AI build-time slider times its speed handicap rounded to single precision before the item's time; the engine multiplies in its own order. The product may differ by one ulp at slider positions whose factor is not exact in single precision; bench a computer build at a non-default slider for the finishing tick. Done: the engines multiply the slider, the handicap and the time in an x87 register at the 64-bit precision they set for the game step and store a single once (read from the executables, static); STA64 keeps the slider-handicap product exact and rounds the same way (`sta_content::build_time::extended_product`), so no bench is needed for the rounding.
