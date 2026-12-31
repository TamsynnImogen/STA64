# Roots repulsion field, cloak default, aura auto-off and boarding flight (#2399, part of #2387)

## Follow-ups

- [x] `timeBetween` (Roots): every Roots affector's pulse timer runs at twice its rate through a short window before it runs out (read from the executable, static), so Roots pulses a little more often than every `timeBetween`; the wave ring in crates/sta64 (render/stock/wave_lights.rs) still pulses every interval. Render-side; tracked on #2387. (done: the ring beats by `sta_sim::specials::affector_pulse_period`; odf-roots-small-keys)
- [ ] Fleet Operations 4 and Roots: a repulsion field fired by a hook cannon flies to its target as from a launcher. Its hit does nothing to stations; a craft loses its engines for the time and is pushed away from the shooter (read from the hook, static). Follow it (#2399).
