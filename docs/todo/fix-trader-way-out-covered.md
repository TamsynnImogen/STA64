# Way out of a visiting trader (fix/trader-way-out-covered)

- [ ] The map edge a visiting Ferengi trader leaves over is chosen with an eye to stations only (`free_exit_point` in `sta_sim` `ferengi.rs`). Prefer an edge whose point no rocks cover either; today the trader waits where its flight ends for its next visit.
