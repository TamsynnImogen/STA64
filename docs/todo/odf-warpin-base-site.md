# warpIn: a computer side's results fly to its base site (PR #2555)

## Follow-ups

- [x] Review low: a trading station also counts as a mining station when the original founds a base (not when it asks whether a base has one), so an order for one founds a base that is not there yet; STA64 founds only for the `starbase` and `mining` classes (`skirmish/base_sites.rs`, `note_station_order`; read from the executable, static). Done in sweep/2026-12-24-leftovers: it founds a base there, and still does not count when a base is asked for its mining station.
