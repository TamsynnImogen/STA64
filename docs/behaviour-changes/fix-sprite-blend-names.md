# PR #2895: Additive sprites and particles show their full colour

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `additive` on sprite nodes, particles, the warp flash and the construction sprites | all | the colour was multiplied by the picture's alpha, so glows with an alpha channel were dimmed | the whole colour is added, whatever the alpha | the originals ignore the alpha (measured, Armada I, Armada II, FO4 and Roots; FO3 read from the executable, static) |
| `alpha`, `wormhole`, `atmosphere` on particles | all | cut out at half alpha: faint parts vanished, the rest was solid | blended by the picture's alpha, as on sprite nodes | one table serves both (read from the executables, static) |
| no `@tmaterial` name on particles | all | cut out at half alpha | additive, as on sprite nodes | STA64's own rule for a table without a name, now the same for both |
| `translucent` on sprite nodes, particles and Fleet Operations torpedoes | all | blended by the picture's alpha | blended at a fixed half | the originals use a fixed half (measured, Armada I, Armada II, FO4 and Roots; FO3 read from the executable, static) |
| additive sprites and other additive parts on the general material of a cloaking or building ship | all | switched to blending: drawn over what is behind while they faded | stay additive and lose their light with the fade | STA64's own rule, the one additive hull parts have (not measured) |
