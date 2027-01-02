# Roots repulsion field, cloak default, aura auto-off and boarding flight (#2399, part of #2387)

## Follow-ups

- [x] `timeBetween` (Roots): every Roots affector's pulse timer runs at twice its rate through a short window before it runs out (read from the executable, static), so Roots pulses a little more often than every `timeBetween`; the wave ring in crates/sta64 (render/stock/wave_lights.rs) still pulses every interval. Render-side; tracked on #2387. (done: the ring beats by `sta_sim::specials::affector_pulse_period`; odf-roots-small-keys)
