# Game setup: AI build-time, AI resource-cost and unit cost sliders

## Needs your check

- [?] Stock Armada II's advanced setup places the three sliders in STA64's own interim rows (two to a row under the build-time modifier, the map depth below them): the original's single-player and multiplayer screens are not measured. Bench: the original's control positions and captions.
- [?] The lobby shows the three sliders in interim regions above the chat log, which gives up their height: the original's multiplayer advanced options are a separate dialog. Bench: whether the stock and the hook lobbies offer all three to the host there.
- [?] The captions (`AI build time`, `AI resource cost`, `Unit cost`, each as a percentage of the factor) are STA64's own; the originals' slider labels are not measured.
- [?] Fleet Operations hooks: the build-cost getters' arithmetic (unit cost modifier times the handicapped AI factor, then truncated) is taken to be the stock engine's; the hooks' own getters were not read separately.

## Follow-ups

- [x] A computer team's build time takes the AI build-time slider times its speed handicap rounded to single precision before the item's time; the engine multiplies in its own order. The product may differ by one ulp at slider positions whose factor is not exact in single precision; bench a computer build at a non-default slider for the finishing tick. Done: the engines multiply the slider, the handicap and the time in an x87 register at the 64-bit precision they set for the game step and store a single once (read from the executables, static); STA64 keeps the slider-handicap product exact and rounds the same way (`sta_content::build_time::extended_product`), so no bench is needed for the rounding.
