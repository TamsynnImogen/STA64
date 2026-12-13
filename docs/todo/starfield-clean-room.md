# Starfield defaults and tests use STA64's own values

## Needs your check

- [?] Doubtful, left as is: `TILE_TEXELS` (512) and `STAR_INDEX_LIMIT_FALLBACK` (32) in `crates/sta64/src/render/space.rs` and `STARFIELD_RADIUS` in `crates/sta64/src/map/sky.rs` are STA64 choices or unmeasured interim values, not clearly copied; check whether they match a stock value and replace them if so.
